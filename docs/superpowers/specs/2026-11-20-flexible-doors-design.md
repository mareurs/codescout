---
id: e95e3c9b5a57519c
kind: spec
status: draft
title: 'Flexible doors: repair an input that has one sensible reading, at the two entry points, and report every repair (design)'
owners:
- marius
tags:
- flexible-doors
- input-repair
- tool-surface
topic: flexible doors
anchors:
- src/cli/call.rs#call_tool sha256:e888a98406790815c8c74e8e0c62d7dfa750b466e79f4747e57681435ebf220f
- src/tools/core/param_alias.rs#normalize_params sha256:4a2393e323267dc03a8e89ce0c2122baeb65be7c68e1462d39c6e2d9ea59a1c2
- src/tools/core/types.rs#Tool/call_content sha256:19970f9a658dc18adf284894de694f539bd85c16d4c5a5a53e372678ad45e23d
- src/tools/core/types.rs#merge_param_corrections sha256:5c35ee1678f251a51682dfadd06d9efebb5619a6f436067f579e2ea3d6254220
- src/librarian/tools/update.rs#apply_body_edits sha256:e8a622a87a070ae656b71d3612dfdfee75bb7dcafdaf750658eb1cb4b51fe882
---

# Flexible doors: repair an input that has one sensible reading, at the two entry points, and report every repair (design)

## Intent

The operator, 2026-11-20: the doors must be flexible. The tool, not the agent, carries the work of getting an input right. When an input has one sensible reading, the door takes it, does the work and says what it changed. An error reaches the agent only when the door cannot decide alone. Recorded as the horizon direction `[[2026-11-20-the-doors-repair-an-input-that-has-one-sensible-reading-code]]`.

A door here is every way an agent reaches a codescout tool: the MCP server, and `codescout call <tool>` (the door used by `codescout py` scripts and by box verbs, through `src/cli/py/codescout.py`).

This design is step one of that direction: deterministic repairs. No heuristic met its evidence bar for this step (see the model). A small model (Haiku) is out of this step by the operator's choice (2026-11-20, "A"): it comes in a separate plan, after a measurement shows which errors remain.

## The law this extends

`docs/adrs/2026-07-10-repair-and-continue-input-handling.md (deleted; git log --all -- docs/adrs/2026-07-10-repair-and-continue-input-handling.md finds it)` (accepted; the decision is now `docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md`) already says it for the MCP tools: when a tool can deterministically infer the intended input, it repairs, executes and attaches a note under `corrections`; `RecoverableError` is kept for input that is missing or ambiguous; a write has a higher bar than a read ("auto-accepting an explicit write target is safe; auto-guessing a write target must still hard-error"). Its Amendment 2026-09-10 moved alias repair to the one chokepoint `Tool::call_content` (`src/tools/core/types.rs`) and fixed the field name: `corrections`, one vocabulary.

What this design adds:

1. The second entry point. `codescout call` (`call_tool`, `src/cli/call.rs`) does not pass through `Tool::call_content`. It calls `normalize_params` and throws away the corrections it returns, so a door repair is silent today. (Since 2026-12-14, for a server tool `run_server_call` reports the advisory of `normalize_params` in the answer; `run_recorded_tail`, which runs the `doc` and `librarian` tools, still drops the corrections.)
2. Scalar repairs for the librarian tools. They deserialize their arguments with serde (`serde_json::from_value` into an `Args` struct, about 35 sites in `src/librarian/tools/`), so the lenient helpers of `src/tools/core/params.rs` (`optional_u64_param`, `optional_bool_param`) never reach them.
3. A catalogue of shape repairs inside `doc`, chosen by measurement.

## Evidence

Measured 2026-11-20 on this checkout's `usage.db` (14 days), release binary built 2026-11-20 16:23, `experiments` at `83981423a`.

- MCP `doc`: 243 of 5814 calls failed (4.2%). Grouped by the first 38 characters of `error_msg`:

| Class | Calls | Root sessions | Repair in this design |
|---|---|---|---|
| Worktree write block | 42 | 21 | none: [[capability-proposals:CAP-15]], an operator decision |
| `body_edits` item without `heading` | 14 | 10 | D2 covers 10 of the 14 (below) |
| `old_string` not found in the section | 12 | 9 | none in this step (H1 dropped, see the model) |
| `insert_after` without a body | 9 | 4 | none (missing input) |
| `body_edits` action `append` | 9 | 2 | D1 |
| `start_line`/`end_line` are file lines | 8 | 4 | none (not measured which reading) |
| `create` missing required fields | 8 | 7 | none (missing input) |
| filter leaf with two fields | 7 | 4 | D3, deferred to the cutover |
| `unknown action 'read'` | 6 | 3 | G2 |
| filter op not an object | 6 | 5 | D3, deferred to the cutover |
| `patch` must be an object | 6 | 4 | not classified further |
| `closed` sent as a `patch` field | 5 | 5 | D4, deferred to the cutover |
| `body_edits` item without `action` | 5 | 3 | none (no single reading) |
| `unverified` sent as a `patch` field | 3 | 3 | D4, deferred to the cutover |

- The 14 `body_edits` calls without `heading`, read one by one by the builder check (2026-11-20, `usage.db`): 4 have `action: "edit"`; 6 have `old_string` and `new_string` and no `action` (`apply_body_edits` reports the missing heading first, so they are filed in this class); 4 are `insert_after` with no heading, which has no single reading.
- The 16 `old_string not found in section` failures of the same window carry the tier of `diagnose_scoped_miss` (`src/tools/markdown/edit_markdown.rs`): 11 `no_similar_match`, 5 `visible_drift`, 0 `whitespace_invisible`.
- Type errors on every MCP tool (match on `invalid type`, `expected a boolean`, `expected usize`, `unknown action`, `unknown variant`): `doc` 6, `memory` 5, `librarian` 1. Small, but cheap to repair at the chokepoint.
- The door, 7 near-miss inputs sent by a probe script (`limit` as `"3"`, `full` as `"true"`, a key with `.md`, a key as a repository path, `action: "read"`, `status` at top level, a heading without `##`): 5 refused, 2 accepted. The script is `door_nearmiss.sh` in the session scratchpad of `15caa73b`; this design turns it into a test.
- Instrument limits: the classes come from a prefix group-by, so one class can be split over two rows. The probe inputs are synthetic. Which failed calls were retried with success was not counted.

## Goals

1. A call through either entry point that differs from a valid call only by a repair of this catalogue succeeds, and its answer names each repair under `corrections`.
2. One scalar and enum repair function, called by both entry points, so they cannot drift.
3. The door reports the alias corrections it already applies.
4. On a write, a repair is applied only when its rule's condition makes the reading the only one; otherwise the call is refused exactly as today.
5. The measured share of failed `doc` calls without the worktree class (201 of 5814, 3.5%) falls, measured 14 days after the binary ships.

## Non-goals

- A model call (Haiku). A later plan.
- Repairs of document identity in `src/librarian/tools/doc_ref.rs` (a key with `.md`, a repository path, an uppercase key). That file has more than 1100 changed lines on `integration/identity-e4-e8-20261117` and more than 1500 on `feat/e4c2-contract-20261120`; these repairs wait until E4c reaches `experiments`.
- The worktree write block: [[capability-proposals:CAP-15]] in `docs/trackers/capability-proposals.md`.
- D3 (filter shapes) and D4 (frontmatter keys sent as `patch` fields), until E4c reaches `experiments`, which is at the cutover window. Agreed 2026-11-20 with the E4c-2 controller session (`codescout-91`, `71d13fb6`, through a read-only fork): `find.rs` conflicts with its Task 3; `doc_ref.rs`, `artifact.rs` and `cite_text.rs` change under its Task 6 and fix wave; and on MCP, D4 is unreachable without a change to `artifact::preflight`, which runs before the worktree guard (`LibrarianAdapter::call`, `src/librarian/adapter.rs`; `update::preflight` is `parse_args`, and `UpdatePatch` has `deny_unknown_fields`). Their rules stay in the catalogue below, marked deferred.
- A whitespace-tolerant match for `old_string` (H1 of the first draft). `diagnose_scoped_miss` already shows the closest match, and in 14 days no miss was a whitespace-only miss (Evidence).
- Guide delivery through the door (`_guide_hint`). The door answers carry none today. It is a separate gap; the `corrections` note is the teaching this design adds.
- The box verbs' own input checks in Python (`read_input` in `.codescout/scripts/<box>/add.py`). Their `doc` calls go through the door and get its repairs; their own checks do not change in this step.

## Anti-goals

- A repair that changes what the caller meant. Each rule names the condition that makes its reading the only one.
- A silent repair. Every repair is in the answer.
- A repair that makes a refusal less informative. When a rule does not apply, the error is the one the tool gives today.
- A larger advertised schema. Repairs live in code; no description or schema text grows (the tool surface is near its budget, `TOOL_SURFACE_CHAR_BUDGET`).

## The model: the repair catalogue

Each rule says when its reading is the only one. A rule that does not meet its condition does nothing, and the call fails as it does today.

**G: generic, by the tool's schema, at both entry points.** For each top-level property of the input whose schema entry is one plain type:

- **G1 scalar.** A string whose whole trimmed text parses as an integer, for a property typed `integer`, becomes that integer; the same for `number`. A string `"true"` or `"false"` (any case), for a property typed `boolean`, becomes the boolean. A number, for a property typed `string`, becomes its decimal text. A property whose type is a list of types, or a union, or has `oneOf`/`anyOf`, is left alone.
- **G2 enum.** A string that is not a member of the property's `enum` but equals a member when compared without case becomes that member. A per-tool table of value aliases maps a known wrong word to its member; the first entry is `doc` `action`: `read` to `get`. An alias applies only when its target is in the tool's callable enum.

The schema is the callable one, `Tool::input_schema()` (for `doc`, `Artifact::input_schema`, not the advertised subset of `src/librarian/advertised.rs`), so a hidden action still repairs.

**D: domain repairs, inside `doc`, beside the repairs it already has** (`filter::repair_inverted_leaves`, the top-level lift of `update`):

- **D1.** A `body_edits` item with `action: "append"` becomes `insert_after` with the default `at` (`end-of-section`), which adds the content at the end of the named section (`src/tools/markdown/edit_markdown.rs`, `insert_after`). Only when the section has no subsection: `end-of-section` is the end of the whole subtree (`compute_section_end`), so in a section with subsections the text would read as part of the last child, a second reading. Then the item is refused as today.
- **D2.** A `body_edits` item with no `heading`, with an `old_string`, and with either `action: "edit"` or no `action` and a `new_string` (only `edit` takes `old_string` and `new_string`), gets the heading of the section that holds `old_string`, and `action: "edit"` when it had none, when `old_string` occurs exactly once in the whole body; `^` when that occurrence is in the preamble. Zero or more than one occurrence: refused as today. Measured: this covers 10 of the 14 calls of its class.
- **D3 (deferred to the cutover).** A filter leaf with more than one field, each of which is a valid leaf on its own, becomes `{and: [leaf, leaf, ...]}`. A leaf whose op value is a scalar (`{"status": "open"}`) becomes `{"status": {"eq": "open"}}`. Both in `src/librarian/filter.rs` next to `repair_inverted_leaves`. That one runs only in `find` today (`src/librarian/tools/find.rs`, its one caller); D3 and the inverted-leaf repair also run on `entry_filter` of `get`, which takes the same filter AST. *(Session's call.)*
- **D4 (deferred to the cutover).** A `patch` key that is not a patch field but is already a key of the document's frontmatter (`closed`, `unverified`, and the like) moves into `patch.extra`. A key that is in neither stays refused, so a typo such as `stauts` is not filed as a new frontmatter key.

**H: heuristics.** None in this step. The one candidate of the first draft (H1, a whitespace-tolerant `old_string`) is a non-goal: the existing refusal already shows the closest match, and the measured misses are not whitespace misses.

## The architecture

```
MCP client ──► Server ──► Tool::call_content ──┐
                                                ├──► repair_by_schema(schema, &mut input) ──► tool.call(input)
codescout call / py / box verbs ──► call_tool ─┘          (G1, G2)                               (D1, D2 inside doc)
```

- **One function, two callers.** A new function (name and module left to the builder; the natural home is beside `normalize_params` in `src/tools/core/`) takes the callable schema and the input, mutates the input in place and returns the list of repairs. `Tool::call_content` calls it right after `normalize_params`; `call_tool` calls it right after its own `normalize_params`. It is a function, not a trait: there are exactly two callers, and a third (a `codescout mem` CLI of [[capability-proposals:CAP-14]] step 2) would call the same function.
- **Reporting.** The repairs go under `corrections` in the answer, merged by `merge_param_corrections` (`src/tools/core/types.rs`) beside the `param_aliases` key, so one call can carry both. Each repair names the parameter, the value received, the value used and the rule (G1, G2, D1, D2). The domain repairs D1 and D2 run in `update.rs`, whose `corrections` is a `Vec<String>` of prose notes today (`call`, `let mut corrections: Vec<String>`), not an object; D1 and D2 add their notes to that array as text that names the rule, and the array keeps its shape (its `is_array()` tests stay). Only `find.rs` writes an object (`{filter, hint}`). `merge_param_corrections` already has an arm for the bare-array shape. *(Session's call: reshaping the array is churn for the deferred step to decide.)*
- **The door reports.** `call_tool` keeps the corrections of `normalize_params` and of the new function and merges them into the tool's answer. When the answer is not a JSON object (a tool that answers `"ok"`), the door writes the corrections as one line on stderr, `codescout call: repaired input: ...`, and leaves stdout unchanged. *(Session's call: the ADR lets `"ok"` tools repair silently on MCP; on the door, stderr carries it without changing the answer that scripts parse.)*
- **The door adopts Ruling 6.** `Tool::call_content` refuses a write when two aliases compete for one canonical key and the canonical was not sent (`superseded_by`, the ADR's Ruling 6). `call_tool` today keeps the first alias without a word. With this step the door refuses the same writes with the same message, because Goal 2 forbids drift between the two entry points. A script that sent two aliases for one key was already writing a value it could not choose. *(Session's call.)*
- **The write asymmetry stays.** G1 and G2 apply to writes too, because the value the caller sent is explicit and the rule only changes its type or spelling. D2 applies to a write because the section follows from a unique match in an explicit document; it is not a guess. D1 applies only where its reading is the only one (no subsection).
- **Order.** Alias normalization, then `repair_by_schema`, then the tool, which runs D1 and D2 at its own input boundary (`apply_body_edits`). The core validators stay strict (`filter::compile` still refuses an unknown field), as the ADR asks. On MCP, `LibrarianAdapter::call` runs `artifact::preflight` for a `doc` write before the tool; `repair_by_schema` runs before it (in `call_content`), so a G1 or G2 repair reaches the preflight already repaired. D1 and D2 are inside `apply_body_edits`, which the preflight does not run, so the preflight neither refuses nor sees them.

## Approaches

The operator chose A on 2026-11-20.

- **A (chosen): a schema-driven function at both entry points, and domain repairs in the tool.** One place for the generic repairs, two real callers, and a report through the existing `corrections` field. It depends on the schema being precise, and nested objects (the filter AST, `patch`) are handled by the domain repairs, not the generic ones.
- **B (rejected): a lenient serde deserializer on each field of the about 35 librarian `Args` structs.** Precise, but a deserializer cannot report a correction to its caller, which is the defect the ADR amendment found in the path helpers that return `&str`; and a field is easy to miss.
- **C (rejected): catch the error and retry with a coerced value.** The error text does not name the field (measured: `invalid type: string "3", expected usize`), and recognising a failure by its message text is already a filed bug class (`docs/boxes/quality/bugs/2026-11-22-the-memory-write-lock-timeout-is-recognised-by-comparing-the.md`).

## Constraints

- The advertised tool surface does not grow (`tool_surface_under_budget`, `src/server.rs`).
- `doc_ref.rs`, `filter.rs`, `find.rs` and `get.rs` are not touched in this step (see Non-goals).
- Measured with `git diff --stat experiments...<branch>` on 2026-11-20: `src/cli/call.rs`, `src/tools/core/types.rs`, `src/tools/core/param_alias.rs`, `src/tools/core/params.rs` and `src/tools/markdown/edit_markdown.rs` have no change on `integration/identity-e4-e8-20261117` or `feat/e4c2-contract-20261120`. `src/librarian/tools/update.rs` changes on `feat/e4c2-contract-20261120` only at the `parse_args` hint (near line 525) and at the result of `call` (near line 1014), not in `apply_body_edits` or the `corrections` array (diff read). `tests/cli_call.rs` changes by 21 lines there; the E4c-2 controller has no objection to new tests in it. `src/librarian/filter.rs`, `find.rs` and `get.rs` change by 171 to 345 lines on both branches. `src/librarian/adapter.rs` and `src/librarian/tools/artifact.rs` change too, so this step does not edit them.
- The answer of the door stays a JSON object on stdout for an object answer; scripts parse it (`src/cli/py/codescout.py` returns it unchanged).
- Work happens in a worktree off `experiments` and lands by the repository's route (`docs/RELEASE.md`); the gate runs on the exact commit that lands.

## Tests that decide it

- Each rule has a test that is red before the change and green after, and a mutation of the rule's condition that turns a test red (`./scripts/mutation-probe.sh`).
- For each of G1, G2, D1 and D2: a positive case (repaired, named in `corrections`) and a case that looks close but has two readings or none (refused exactly as before). For D1, a section with a subsection is such a case; for D2, an `old_string` that occurs twice, and one that occurs nowhere.
- The door refuses an ambiguous alias pair on a write with the message `call_content` gives, and still accepts it on a read.
- The door: the seven near-miss inputs of the probe script, as a test on the real binary (`tests/cli_call.rs`, `CARGO_BIN_EXE_codescout`). Expected after this step: `limit` `"3"`, `full` `"true"` and `action` `read` succeed with corrections; the two identity inputs are still refused (Non-goals); the two that pass today still pass.
- The same inputs through the MCP path (`Tool::call_content`), so the two entry points give the same repairs.
- A door answer that is not an object carries the stderr line and an unchanged stdout.
- A test that a repaired call writes a `usage.db` row with the repaired input, or with the original input and the corrections (the builder decides which, and says so in the plan).

## Measurement after it ships

Rerun the 14-day classification of failed `doc` calls (the query is in this session's scratchpad as `doc_failures.sql`; the plan should commit it as a probe in `docs/PROBES.md` or as a `residuals` verb) 14 days after the rebuilt binary runs. The baseline without the worktree class is 201 of 5814 (3.5%). Report the share, the classes that remain, and how many `corrections` the repaired calls carried. File it in the `residuals` box as a measurement.

## Left to the builder

- The name and module of the repair function, and the exact key under `corrections` for its entries (the shape of each entry is fixed above: parameter, received, used, rule).
- Whether the value-alias table is a method on the tool trait, like `param_aliases()`, or a table keyed on the tool name. `librarian_param_aliases` lives in `src/librarian/adapter.rs`, which this step does not edit, so a librarian table goes elsewhere.
- What the `usage.db` row records for a repaired call.

## Revisit when

- A repair turns out to be wrong in use (the agent undoes it in the next call): tighten its condition or remove it, as the ADR's own revisit line says.
- E4c lands on `experiments` (the cutover window): D3, D4 and the identity repairs become the next step.
- The measurement shows a large class with one reading that this catalogue misses, or the remaining classes need a model: the Haiku plan.
