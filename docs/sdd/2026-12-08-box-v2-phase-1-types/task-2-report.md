# Task 2 report: a readme names its type(s); `parse_schema` expands them

Status: DONE_WITH_CONCERNS. Commit `218d4e688` on `box-v2-types`.

## Implemented

- `src/librarian/lifecycle/schema.rs`
  - `KEY_TYPE`, `KEY_TYPES`, placed after `KEY_LIFETIME` in `SCHEMA_KEYS` (27 -> 29).
  - `CollectionSchema`: `types`, `kind_statuses`, `kind_initial`, `verbs`, and `initial_for(kind)`.
  - `SchemaError`: `UnknownType`, `TypeKeyBesideType`, `TypeAndTypes`, `TypeConflict`, each with a `Display` text.
  - `parse_schema` calls `expand_types` first, returns its errors, else reads the expanded frontmatter.
  - `present`, `string_of`, `string_list` are `pub(super)` so `types.rs` reuses them.
- `src/librarian/lifecycle/types.rs`
  - `TypeFacts`, `expand_types`, and a private `merge(&[&TypeDef])` that holds the merge rules.
- `.codescout/key-space.toml`: excludes `src/librarian/lifecycle/types`.
- Guard tests: bug type vs. issues template (commented as temporary), no kind in two core types, file stem equals `name`.

## TDD evidence

RED: `scripts/with-slot.sh cargo nextest run -p codescout --no-default-features schema::tests`
-> exit 101, 33 compile errors: `merge`, `KEY_TYPE`, `KEY_TYPES`, `initial_for`, the four variants and the four fields not found; `SCHEMA_KEYS[27]` out of bounds (length 27).

GREEN: `-E "test(lifecycle::schema::tests) | test(lifecycle::types::tests) | test(lifecycle::collection::tests)"` -> 132 run, 132 passed.

Final code:
- `-E "test(cli::boxes) | test(librarian)"` -> 5041 run, 5041 passed (this filter is wider than the 1897 baseline's `librarian::lifecycle`).
- `cargo clippy --workspace --all-targets --no-default-features -- -D warnings` -> clean.
- `./bundled/fmt-mine.sh --check` -> clean; pre-commit hooks passed.
- `codescout key-gate`: the four type files show as excluded. Its full mode reports 37 problems, the same count before and after staging, none under `types/`.

The three guard tests state facts that already held, so they had no RED run. I did not mutate the files to see them fail.

Not run (per the brief): the full gate, `local-embed` builds, `rb.sh`.

## Where the brief did not match the code

1. "14 literal `CollectionSchema { .. }` constructions": there is one, in `parse_schema`. The other matches are `fn ... -> CollectionSchema {` signatures that call `parse_schema` or `collection_readme`. So `write/tests.rs`, `entry.rs`, `commit.rs`, `collection.rs`, `refs.rs` and `plan/tests.rs` are unchanged and not in the commit.
2. `Lifetime` has `name()`, not `word()`. The template test needs neither: a template's `extra` already holds `lifetime`. The test is in `schema.rs`; it reaches `cli::boxes::templates` from test code.
3. The merge rules do not say which `what` a clash in `hints` or `files` takes. `hints` is keyed by status -> `status`; `files` is keyed by entry kind -> `kind`.
4. No two core types clash, so the clash rules are tested with synthetic types through `merge`.

## Added beyond the brief's tests

Clash and merge rules (`types.rs`), wrong-shaped `type`/`types` values, the four `Display` texts, `type: null` as legacy, `initial_for` fallback, a non-empty guard on the template test.

## Self-review notes and concerns

- `memory_setup` (`src/cli/boxes/write.rs`, near line 940) still writes `entry_kinds` and other type keys into a readme. On a typed readme that is now `TypeKeyBesideType`. The plan's Task 3 covers it; until then the gap is open. No built-in template names a type yet.
- A typed readme with a type error reports only the type errors; other schema problems appear on the next parse. This is what the brief orders.
- `types: [bug, bug]` is refused as a kind clash that names `bug` twice. It follows "a kind in two types is a conflict"; no special case.
- In a mixed ledger, `entry_cap` of one type (law: 8192) limits every kind of the collection. This is the brief's "largest present" rule; worth knowing before a preset mixes `law` with another type.
- `fmt-mine.sh` refused `schema.rs` as UNKNOWN ownership (my script edit left no provenance record). I ran the narrow `rustfmt` form it prints: the worktree is assigned to this task and all uncommitted hunks were mine.
- Docs: a grep of `docs/manual`, `src/prompts` and `src/tools` for `shared_anchor_kinds|judged_kinds` found no list of readme keys to update. Prompt surfaces for `type:` are Task 7.

## Fix round 1: a required field binds only the kinds of its type

Commit `26ef9cbb5`.

Finding: `types: [bug, task]` made `severity` required on a `task` or `residual` entry.

Change:
- `schema.rs`: `CollectionSchema::kind_required` and `required_for(kind)` (`kind_required[kind]`, else `required_fields`). `required_fields` stays the union.
- `types.rs`: `TypeFacts::kind_required`, filled per kind from its type (empty set when the type requires nothing).
- `write.rs`: `new_entry` asks `required_for(input.entry_kind)`; `apply_fields` (behind `change_fields` and `update_entry`) asks `required_for` the `entry_kind` of the document.
- No validation of an existing entry needed a change: `FieldRequired` is raised only by `new_entry`, and `validate_entry` reports no missing field.
- `src/cli/boxes/open.rs` (the card) is unchanged, per the ruling.

Covering tests:
- `schema::tests::a_required_field_belongs_to_the_kinds_of_its_type`
- `schema::tests::a_legacy_readme_requires_its_fields_of_every_kind`
- `write::tests::a_required_field_of_one_type_binds_no_kind_of_another`
- legacy behaviour on writes: the existing `a_required_field_is_demanded_at_add_and_of_no_existing_entry` and `an_edit_cannot_remove_a_required_field_that_the_entry_holds`
- `kind_required` is also asserted empty in the two legacy-readme tests.

RED, in three steps (`-E "test(lifecycle::schema::tests) | test(lifecycle::write::tests)"`):
1. Tests only: 7 compile errors (`required_for`, `kind_required` not found).
2. Schema side added, `write.rs` untouched: 205 run, 1 failed; a new `task` refused with `FieldRequired { field: "severity" }`.
3. `new_entry` fixed only: the same test failed on the delete from a `task` with `[FieldKept("severity")]`.

GREEN:
- `scripts/with-slot.sh cargo nextest run -p codescout --no-default-features -E "test(cli::boxes) | test(librarian)"` -> 5044 run, 5044 passed.
- `scripts/with-slot.sh cargo clippy --workspace --all-targets --no-default-features -- -D warnings` -> clean.
- `./bundled/fmt-mine.sh --check` -> clean (formatted with the narrow `rustfmt` form on the four files); pre-commit hooks passed.

Left for the card's task: `open.rs` still marks `severity` as required for the whole collection in a mixed ledger.
