# Final fix wave report (Box v2 phase 1)

Status: DONE_WITH_CONCERNS (concerns are design refinements and one TDD gap, listed at the end).
Base: 8605b71ff. Branch box-v2-types. Nothing pushed, nothing installed, `rb.sh` not run, no `workspace(activate)`.

## Commits

| SHA | Items |
|---|---|
| e6f917d9c | 1, 3 (schema.rs) |
| 5123defb4 | 6 (check.rs, readme.rs, one pin in tests/cli_box.rs) |
| 4989827f5 | 2, 4, 5, 9 (mod.rs, natural.rs, core.rs, run_verb.rs, create_lifecycle.rs, tests/cli_box.rs) |
| 9f35eac0e | 7, 8 (the spec) |

## Per item

### 1. UnknownType wording (`SchemaError::UnknownType`, schema.rs)
New text: `this codescout (0.15.0) does not know type "record", only bug, decision, law, task; update codescout if a newer one defines it, else use one of those`. The version is `env!("CARGO_PKG_VERSION")`, so it costs nothing. One `; `, remedy starts with an imperative verb.
Pin: `schema::tests::a_type_error_reads_as_problem_semicolon_remedy` (exact text); `an_unknown_type_is_refused_with_the_known_names` still holds.
TDD: I changed the pin first, then the code, and ran the test only after the change (green). The red was checked afterwards by putting the old `#[error]` text back: the test fails with `left: "type \"bugs\" is not a type; ..."`, `right: "this codescout (0.15.0) does not know ..."`. File restored (git status clean).

### 2. A refused natural verb shows its date form (`natural.rs`, `mod.rs`)
`natural::apply` now returns `Option<natural::Reading { note, usage }>`; `usage` is the existing `natural::usage` line, set when the target class `needs_revisit()`. `target` returns the collection address too, so nothing is resolved twice. `with_reading` adds the usage as a second note when the rewritten call was refused (`out.code != 0`) and the refusal names `revisit_by`. Text: `note: codescout box work/items block <entry> '{"fields":{"revisit_by":"YYYY-MM-DD"}}' (read as `edit <entry> --status blocked`)`; `--json`: the same string in the existing `notes` array of the refusal object (no new key).
Pins: `cli_box::a_natural_verb_refused_for_a_missing_date_shows_the_form_that_gives_it` (`block` on task, `enforce` on law/gotcha; text and `--json`, exit 2, entry unchanged); `a_natural_verb_refused_for_another_reason_adds_no_usage` (`block` on a bug).
TDD: first run failed for the right reason (`block: NOT DONE ... fix each problem named; fix each problem named` plus only the read-as note, no form).

### 3. `type`/`types` on a non-ledger readme (`parse_schema`)
New `SchemaError::TypeOnNonLedger { lifetime }`: ``` `type` or `types` is set on a stream, and a type belongs to a ledger; delete it, the stream holds entries of any type ``` (same for scratch). Pushed in `parse_schema` when the lifetime is not `ledger` and the readme named a type.
Pin: `schema::tests::a_type_on_a_stream_or_a_scratch_readme_is_refused_naming_the_lifetime` (both lifetimes, `type:` and `types:`; the error list is exactly that one error; one `; `; a ledger still parses).
TDD: red 1 = compile error (variant missing); red 2 = variant added, check absent: `unwrap_err()` on an `Ok` (the schema was accepted with the type's lifecycle). Then green.

### 4. `help <unknown verb>` lists the type's verbs (`core.rs`, `run_verb.rs`)
One function `core::verb_lists(own, typed)` builds `its verbs: ...; verbs of its type: ...; core verbs: ...`; `run_verb_with` and `help_text` both call it. The help text is now `no verb "nope" in box "k"; its verbs: ...; verbs of its type: ...; core verbs: ...` (comma-joined like the refusal; it was `core verbs: <space list>; verbs of the box: ...`).
Pins: `core::tests::help_of_an_unknown_verb_lists_the_verbs_of_the_type_when_the_box_has_one` (typed and untyped); `run_verb::tests::the_refusal_and_the_help_of_an_unknown_verb_end_with_the_same_lists` (equality of the tail).
TDD: the core test failed first (panic at the typed assertion). I did not read the other two failures one by one before implementing.

### 5. Untyped collection: no `verbs of its type: none`
`verb_lists` leaves the segment out when the typed list is empty (a collection that names no type has no natural verbs; every core type has verbs).
Pins updated: `run_verb::tests::a_missing_verb_is_not_done_and_lists_the_verbs_that_exist` (now `its verbs: file; core verbs: add`, and the segment absent), `cli_box::a_refusal_of_a_verb_or_a_template_points_at_the_old_folder` (the pinned line).

### 6. check note for a template not inherited (`readme.rs`, `check.rs`)
`Served` has a new field `not_inherited: Option<(template, lacking types)>`, set where `inherits` is false. `check` pushes one note: `template adr names type decision, which this box does not hold; its sections are not inherited` (about 100 bytes; `types` plural when several are lacking; it lists only the types the box lacks). Note, never a finding: exit code unchanged. The built-in `issues` exception inherits, so it never gets the note.
Pins: `check::tests::a_template_that_names_a_type_the_box_does_not_hold_is_a_note_and_not_a_finding` (untyped `template: adr` gives the exact note, `f.is_empty()`, exit 0; `issues` untyped none; typed `decision` + `adr` none). Existing pin `cli_box::a_box_with_no_type_inherits_nothing_from_a_preset_that_names_one` said `check` answers as for a box with no template line; changed to: same exit code and same answer plus exactly the one note (`notes (1):` ... `names type` ... `does not hold; its sections are not inherited`), for adr, laws and residuals.
TDD: red first (`notes: []` against the expected note). The existing cli_box pin went red after the change, as it should, and was updated deliberately.

### 7. Spec anchors
Command found with `codescout --help`: `codescout anchors <doc>` (shows fresh/changed/gone) and `--reaffirm`. Before: `CollectionSchema` and `builtin` were `changed`. Ran `codescout anchors --project <worktree> --reaffirm <spec>` after the code commits (it hashes committed text), then committed the file. After: all five anchors `fresh`. It wrote only inside the worktree (the main checkout's status shows no change of the spec).

### 8. Spec `bug` row
Now: `may anchor; a bug or friction whose anchor overlaps a live entry's (same file and fragment, or a whole-file anchor) is filed beside it and named as related`. Checked against `anchors_overlap` and `shared_anchor_kinds` in `src/memory/intent/boxes.rs` (the code compares with any live entry holding an overlapping anchor, not only a bug; the row says "live entry's").

### 9. Remedy printed once
Cause: `WriteProblem::Invalid` displays `the result is not a valid entry: <p>; fix each problem named`; the shared `create_lifecycle::problems_text` turned its `; ` into `, ` and the refusal of create/update added `; fix each problem named` again. Fix: `problems_text` takes the held problems of an `Invalid` (joined with ` | `) instead of its own text. Result: `the entry cannot be updated: status "blocked" needs a revisit_by date; fix each problem named`. It also removes the double in the create path and in the anchors path (same helper). `WriteProblem::Invalid`'s own text is unchanged (the scratch path still uses it once).
Pin: `cli_box::a_refusal_of_an_entry_update_says_its_remedy_once` (`edit --status blocked` and `block`, count of the remedy is 1). Also asserted in the item 2 test's refusal path. Red first: count 2. No other test pinned the old doubled text.

## Gate and tests

- Targeted before each commit: `-E 'test(cli::boxes) | test(librarian) | test(memory) | test(prompts) | binary(cli_box)'`: 6295 run, 6295 passed. Clippy `--workspace --all-targets --no-default-features -D warnings`: clean.
- `./scripts/gate.sh` on 9f35eac0e, foreground: exit 0. Python: 2992 passed, 7 skipped, 578 subtests. fmt passed, clippy passed (both feature sets). Lean (`--no-default-features`) nextest: 13913 passed, 91 skipped; doc tests 2 passed, 2 ignored. Default nextest: 14023 passed, 96 skipped; doc tests 2 passed, 2 ignored. `GATE EXITS -> FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0`. Not covered by the gate (its own list): heavy Python suites, server-stack, local ONNX.
- `./bundled/fmt-mine.sh` refused four files (attribution `UNKNOWN`, written by this session); I ran the narrow `rustfmt --edition 2021 src/cli/boxes/check.rs src/cli/boxes/core.rs src/cli/boxes/run_verb.rs tests/cli_box.rs` it printed; `fmt-mine.sh --check` then exit 0. The commit hooks (rustfmt on committed bytes) passed.

## Base-binary comparison

Base: `git archive 1824e4cfb` into `.../scratchpad/fw/src`, `CARGO_TARGET_DIR=.../fw/target`, `GIT_CEILING_DIRECTORIES` set, `cargo build --no-default-features` (rebuilt now, not the Task 7 binary). New: `scripts/with-slot.sh cargo build --no-default-features` of 9f35eac0e. Both in `/home/marius/.cache/cc-tmp/claude-1000/s/643679270383/scratchpad/fw/` (`codescout-base`, `codescout-new`, `cmp.sh`, `out/`). Run from the worktree root with session env unset, same script as Task 7.

| What | Result |
|---|---|
| `box check --json | jq -S .` | identical (1519 bytes each) |
| open and `check --json` of 41 collections, 9 box opens, `box --json` | identical (`diff -r out/base out/new` shows only the line below) |
| `box` (root view) | ONE difference: `templates:` line gains `laws, residuals` (expected; Task 6 presets) |

The expected item 6 note appears nowhere: no box of this repository names a typed template without its type.

## Files changed (vs 8605b71ff)

`docs/superpowers/specs/2026-12-08-box-v2-types-and-roles-design.md`, `src/cli/boxes/check.rs`, `src/cli/boxes/core.rs`, `src/cli/boxes/mod.rs`, `src/cli/boxes/natural.rs`, `src/cli/boxes/readme.rs`, `src/cli/boxes/run_verb.rs`, `src/librarian/lifecycle/schema.rs`, `src/librarian/tools/create_lifecycle.rs`, `tests/cli_box.rs`.

## Concerns

1. Item 2 refinement: the usage note is added only when the refusal text contains `revisit_by`, not for every refused natural verb whose class needs a date. The brief said "the target status needs a date"; without the extra condition `block` on a bug (refused as "not a status of kind") would print a date form that does not help (token economy). Test `a_natural_verb_refused_for_another_reason_adds_no_usage` pins it. Easy to drop if you want the literal reading.
2. Item 9 changes a shared helper: the create and anchors refusals lose the `the result is not a valid entry:` prefix too (they read `the entry cannot be created: <problem>; fix each problem named`). No test pinned the prefix.
3. Item 4 changes the help text of an unknown verb (new wording and order, comma-joined). Tests that pin it only check the prefix and a contains check; they were updated or extended.
4. Item 1: the red run came after the change (see above), not before. The mutation run proves the test pins the text.
5. Item 5 uses "no natural verbs" as the proxy for "names no type". Today every core type has verbs, so the two are equal.
6. Item 3 only refuses at `parse_schema`; I did not search for readmes in other repositories that set `type` on a stream (this repository's gate and the 41 collections of the comparison are clean).
7. `box check` of a box whose template is not inherited now lists the note in `--json` `notes` too (the same field the missing-template note uses).
