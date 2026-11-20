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
---

# Flexible doors: repair an input that has one sensible reading, at the two entry points, and report every repair (design)

## Intent

The operator, 2026-11-20: the doors must be flexible. The tool, not the agent, carries the work of getting an input right. When an input has one sensible reading, the door takes it, does the work and says what it changed. An error reaches the agent only when the door cannot decide alone. Recorded as the horizon direction `[[2026-11-20-the-doors-repair-an-input-that-has-one-sensible-reading-code]]`.

A door here is every way an agent reaches a codescout tool: the MCP server, and `codescout call <tool>` (the door used by `codescout py` scripts and by box verbs, through `src/cli/py/codescout.py`).

This design is step one of that direction: deterministic repairs and the heuristics that only propose. A small model (Haiku) is out of this step by the operator's choice (2026-11-20, "A"): it comes in a separate plan, after a measurement shows which errors remain.

## The law this extends

`docs/adrs/2026-07-10-repair-and-continue-input-handling.md` (accepted) already says it for the MCP tools: when a tool can deterministically infer the intended input, it repairs, executes and attaches a note under `corrections`; `RecoverableError` is kept for input that is missing or ambiguous; a write has a higher bar than a read ("auto-accepting an explicit write target is safe; auto-guessing a write target must still hard-error"). Its Amendment 2026-09-10 moved alias repair to the one chokepoint `Tool::call_content` (`src/tools/core/types.rs`) and fixed the field name: `corrections`, one vocabulary.

What this design adds:

1. The second entry point. `codescout call` (`call_tool`, `src/cli/call.rs`) does not pass through `Tool::call_content`. It calls `normalize_params` and throws away the corrections it returns, so a door repair is silent today.
2. Scalar repairs for the librarian tools. They deserialize their arguments with serde (`serde_json::from_value` into an `Args` struct, about 35 sites in `src/librarian/tools/`), so the lenient helpers of `src/tools/core/params.rs` (`optional_u64_param`, `optional_bool_param`) never reach them.
3. A catalogue of shape repairs inside `doc`, chosen by measurement.

## Evidence

Measured 2026-11-20 on this checkout's `usage.db` (14 days), release binary built 2026-11-20 16:23, `experiments` at `83981423a`.

- MCP `doc`: 243 of 5814 calls failed (4.2%). Grouped by the first 38 characters of `error_msg`:

| Class | Calls | Root sessions | Repair in this design |
|---|---|---|---|
| Worktree write block | 42 | 21 | none: CAP-15, an operator decision |
| `body_edits` item without `heading` | 14 | 10 | D2 |
| `old_string` not found in the section | 12 | 9 | H1 (proposal) |
| `insert_after` without a body | 9 | 4 | none (missing input) |
| `body_edits` action `append` | 9 | 2 | D1 |
| `start_line`/`end_line` are file lines | 8 | 4 | none (not measured which reading) |
| `create` missing required fields | 8 | 7 | none (missing input) |
| filter leaf with two fields | 7 | 4 | D3 |
| `unknown action 'read'` | 6 | 3 | G2 |
| filter op not an object | 6 | 5 | D3 |
| `patch` must be an object | 6 | 4 | not classified further |
| `closed` sent as a `patch` field | 5 | 5 | D4 |
| `body_edits` item without `action` | 5 | 3 | none (no single reading) |
| `unverified` sent as a `patch` field | 3 | 3 | D4 |

- Type errors on every MCP tool (match on `invalid type`, `expected a boolean`, `expected usize`, `unknown action`, `unknown variant`): `doc` 6, `memory` 5, `librarian` 1. Small, but cheap to repair at the chokepoint.
- The door, 7 near-miss inputs sent by a probe script (`limit` as `"3"`, `full` as `"true"`, a key with `.md`, a key as a repository path, `action: "read"`, `status` at top level, a heading without `##`): 5 refused, 2 accepted. The script is `door_nearmiss.sh` in the session scratchpad of `15caa73b`; this design turns it into a test.
- Instrument limits: the classes come from a prefix group-by, so one class can be split over two rows. The probe inputs are synthetic. Which failed calls were retried with success was not counted.

## Goals

1. A call through either entry point that differs from a valid call only by a repair of this catalogue succeeds, and its answer names each repair under `corrections`.
2. One scalar and enum repair function, called by both entry points, so they cannot drift.
3. The door reports the alias corrections it already applies.
4. On a write, a repair whose result is not the only reading is never applied: the door refuses and names the ready-to-send input (a proposal).
5. The measured share of failed `doc` calls without the worktree class (201 of 5814, 3.5%) falls, measured 14 days after the binary ships.

## Non-goals

- A model call (Haiku). A later plan.
- Repairs of document identity in `src/librarian/tools/doc_ref.rs` (a key with `.md`, a repository path, an uppercase key). That file has more than 1100 changed lines on `integration/identity-e4-e8-20261117` and more than 1500 on `feat/e4c2-contract-20261120`; these repairs wait until E4c reaches `experiments`.
- The worktree write block: CAP-15 in `docs/trackers/capability-proposals.md`.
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

- **D1.** A `body_edits` item with `action: "append"` becomes `insert_after` with the default `at` (`end-of-section`), which adds the content at the end of the named section (`src/tools/markdown/edit_markdown.rs`, `insert_after`).
- **D2.** A `body_edits` item with `action: "edit"`, an `old_string`, and no `heading`, gets the heading of the section that holds `old_string`, when `old_string` occurs exactly once in the whole body; `^` when that occurrence is in the preamble. Zero or more than one occurrence: refused as today.
- **D3.** A filter leaf with more than one field, each of which is a valid leaf on its own, becomes `{and: [leaf, leaf, ...]}`. A leaf whose op value is a scalar (`{"status": "open"}`) becomes `{"status": {"eq": "open"}}`. Both in `src/librarian/filter.rs` next to `repair_inverted_leaves`. That one runs only in `find` today (`src/librarian/tools/find.rs`, its one caller); D3 and the inverted-leaf repair also run on `entry_filter` of `get`, which takes the same filter AST. *(Session's call.)*
- **D4.** A `patch` key that is not a patch field but is already a key of the document's frontmatter (`closed`, `unverified`, and the like) moves into `patch.extra`. A key that is in neither stays refused, so a typo such as `stauts` is not filed as a new frontmatter key.

**H: heuristics, which only propose.**

- **H1.** `body_edits` `edit` whose `old_string` is not found in the named section, but matches exactly one place of the section when runs of whitespace are compared as one space: refused as today, and the refusal carries the exact text of that place as the `old_string` to resend.

A heuristic never applies a change by itself in this step. On a read, no heuristic of this catalogue exists yet.

## The architecture

```
MCP client ──► Server ──► Tool::call_content ──┐
                                                ├──► repair_by_schema(schema, &mut input) ──► tool.call(input)
codescout call / py / box verbs ──► call_tool ─┘          (G1, G2)                               (D1..D4, H1 inside doc)
```

- **One function, two callers.** A new function (name and module left to the builder; the natural home is beside `normalize_params` in `src/tools/core/`) takes the callable schema and the input, mutates the input in place and returns the list of repairs. `Tool::call_content` calls it right after `normalize_params`; `call_tool` calls it right after its own `normalize_params`. It is a function, not a trait: there are exactly two callers, and a third (a `codescout mem` CLI of CAP-14 step 2) would call the same function.
- **Reporting.** The repairs go under `corrections` in the answer, merged by `merge_param_corrections` (`src/tools/core/types.rs`) beside the `param_aliases` key, so one call can carry both. Each repair names the parameter, the value received, the value used and the rule (G1, G2, D1, ...). The domain repairs D1 to D4 add their entries to the same `corrections` object that `find.rs` and `update.rs` already write.
- **The door reports.** `call_tool` keeps the corrections of `normalize_params` and of the new function and merges them into the tool's answer. When the answer is not a JSON object (a tool that answers `"ok"`), the door writes the corrections as one line on stderr, `codescout call: repaired input: ...`, and leaves stdout unchanged. *(Session's call: the ADR lets `"ok"` tools repair silently on MCP; on the door, stderr carries it without changing the answer that scripts parse.)*
- **The write asymmetry stays.** G1 and G2 apply to writes too, because the value the caller sent is explicit and the rule only changes its type or spelling. D2 applies to a write because the section follows from a unique match in an explicit document; it is not a guess. H1 never writes.
- **Order.** Alias normalization, then `repair_by_schema`, then the tool, which runs D1 to D4 at its own input boundary. The core validators stay strict (`filter::compile` still refuses an unknown field), as the ADR asks.

## Approaches

The operator chose A on 2026-11-20.

- **A (chosen): a schema-driven function at both entry points, and domain repairs in the tool.** One place for the generic repairs, two real callers, and a report through the existing `corrections` field. It depends on the schema being precise, and nested objects (the filter AST, `patch`) are handled by the domain repairs, not the generic ones.
- **B (rejected): a lenient serde deserializer on each field of the about 35 librarian `Args` structs.** Precise, but a deserializer cannot report a correction to its caller, which is the defect the ADR amendment found in the path helpers that return `&str`; and a field is easy to miss.
- **C (rejected): catch the error and retry with a coerced value.** The error text does not name the field (measured: `invalid type: string "3", expected usize`), and recognising a failure by its message text is already a filed bug class (`docs/issues/2026-11-19-the-memory-write-lock-timeout-is-recognised-by-comparing-the-error-message-text.md`).

## Constraints

- The advertised tool surface does not grow (`tool_surface_under_budget`, `src/server.rs`).
- `doc_ref.rs` is not touched in this step (see Non-goals).
- `src/cli/call.rs`, `src/tools/core/types.rs`, `src/tools/core/param_alias.rs` and `src/tools/core/params.rs` have no change on `integration/identity-e4-e8-20261117` or `feat/e4c2-contract-20261120` (measured with `git diff --stat experiments...<branch>` on 2026-11-20); `src/librarian/adapter.rs` and `src/librarian/tools/artifact.rs` do, so a change there needs a check against those branches before it lands.
- The answer of the door stays a JSON object on stdout for an object answer; scripts parse it (`src/cli/py/codescout.py` returns it unchanged).
- Work happens in a worktree off `experiments` and lands by the repository's route (`docs/RELEASE.md`); the gate runs on the exact commit that lands.

## Tests that decide it

- Each rule has a test that is red before the change and green after, and a mutation of the rule's condition that turns a test red (`./scripts/mutation-probe.sh`).
- For each of G1, G2 and D1 to D4: a positive case (repaired, named in `corrections`) and a case that looks close but has two readings or none (refused exactly as before).
- The door: the seven near-miss inputs of the probe script, as a test on the real binary (`tests/cli_call.rs`, `CARGO_BIN_EXE_codescout`). Expected after this step: `limit` `"3"`, `full` `"true"` and `action` `read` succeed with corrections; the two identity inputs are still refused (Non-goals); the two that pass today still pass.
- The same inputs through the MCP path (`Tool::call_content`), so the two entry points give the same repairs.
- A door answer that is not an object carries the stderr line and an unchanged stdout.
- A test that a repaired call writes a `usage.db` row with the repaired input, or with the original input and the corrections (the builder decides which, and says so in the plan).

## Measurement after it ships

Rerun the 14-day classification of failed `doc` calls (the query is in this session's scratchpad as `doc_failures.sql`; the plan should commit it as a probe in `docs/PROBES.md` or as a `residuals` verb) 14 days after the rebuilt binary runs. The baseline without the worktree class is 201 of 5814 (3.5%). Report the share, the classes that remain, and how many `corrections` the repaired calls carried. File it in the `residuals` box as a measurement.

## Left to the builder

- The name and module of the repair function, and the exact key under `corrections` for its entries (the shape of each entry is fixed above: parameter, received, used, rule).
- Whether the value-alias table is a method on the tool trait, like `param_aliases()`, or a table keyed on the tool name, like `librarian_param_aliases` (`src/librarian/adapter.rs`). The second keeps `adapter.rs` untouched only if the table lives elsewhere.
- Where D4 reads the document's frontmatter keys (the update path already reads the file).
- What the `usage.db` row records for a repaired call.

## Revisit when

- A repair turns out to be wrong in use (the agent undoes it in the next call): tighten its condition or remove it, as the ADR's own revisit line says.
- E4c lands on `experiments`: the identity repairs become the next step.
- The measurement shows a large class with one reading that this catalogue misses, or the remaining classes need a model: the Haiku plan.
