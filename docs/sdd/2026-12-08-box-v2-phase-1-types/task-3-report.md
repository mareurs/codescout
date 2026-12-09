# Task 3 report: the lifecycle belongs to the entry's type

Status: DONE_WITH_CONCERNS. Commit `dbcf7755e` on branch `box-v2-types`.

## Implemented

Part A
- `EntryProblem::StatusNotOfKind` and `WriteProblem::StatusNotOfKind` (`status`, `kind`, `allowed` sorted).
- `CollectionSchema::kind_excludes(kind, status)`: the one rule, used by `validate_entry`, `apply_status` and `render_entry`. A status the readme does not declare at all still reports `StatusUndeclared`; a kind no type holds is checked as before.
- `render_entry` also checks, so a new entry (and a tracker migration) gets the direct variant, not `Invalid(..)`.
- Initial status comes from `initial_for(kind)`.
- `write_problem_text`: new arm.

Part B
- `CollectionSchema::default_kind()` as specified.
- `memory_setup` returns `None` when `types` is not empty.

Deferred review findings
- `types: [bug, bug]` is deduplicated in `expand_types` (test `a_type_named_twice_is_that_type_once`).
- A `hints` clash says "hint" (existing clash test updated).
- Test `all_core_types_merge_into_one_readme`.

## Every site that picks a kind or an initial status

Initial status
| Site | Action |
|---|---|
| `lifecycle/write.rs` `render_entry` | `initial_for` |
| `lifecycle/write.rs` `new_entry` (closed date) | `initial_for` |
| `cli/boxes/promote.rs` `target_planned` | `initial_for` |
| `cli/boxes/write.rs` `file` (file-contract gate) | `initial_for` |
| `librarian/tools/create_lifecycle.rs` `entry_mode` | `initial_for` |
| `memory/intent/boxes.rs` `file_entry_in` (gate) | `initial_for` |
| `cli/boxes/open.rs` (card) | unchanged, as the brief says |
| `cli/boxes/write.rs` `set_up_memory` (first `deferred` status for a memory) | unchanged: no core type holds the kind `memory`, so a typed collection refuses the add |
| `tracker_migration/plan.rs` `status_of` | unchanged: the status comes from the mapping |

Kind of an entry that names none
| Site | Action |
|---|---|
| `cli/boxes/write.rs` `file` | `default_kind` |
| `cli/boxes/promote.rs` `target_planned` | `default_kind` |
| `memory/intent/boxes.rs` `file_entry_in` | `default_kind` |
| `memory/intent/decisions.rs` `file_decision` (not in the brief; the `--anchor` add) | `default_kind`, through a new `Declared::default_kind` |
| `librarian/tools/create_lifecycle.rs` `entry_args` | unchanged, see concern 2 |
| `cli/boxes/scratch.rs` `DEFAULT_KIND` and scratch promote | unchanged: scratch boxes have their own fixed readme, and promote passes an explicit kind |
| `cli/boxes/write.rs` `route_add` | unchanged: it picks a collection, not a kind |

## TDD evidence

RED 1: the new tests did not compile (9 errors: no `default_kind`, no `StatusNotOfKind`).

RED 2 (variants declared but never emitted, `default_kind` stubbed to `None`), `test(lifecycle::) | test(cli::boxes::write) | test(tracker_migration::plan)`: 1014 run, 13 failed. Each on the missing behaviour, for example:
- anchored add with no kind on `type: law`: "`--anchor` needs a kind this box anchors, and no kind was given"
- decision add on `types: [task, decision]`: status `open`, expected `accepted`
- memory add on `type: task`: "`entry_kinds` belongs to the type, and the readme names task" (the setup tried to write type keys)

GREEN: `test(cli::boxes) | test(librarian) | test(memory)` with `-p codescout --no-default-features`: 5704 passed, 0 failed. `cargo clippy --workspace --all-targets --no-default-features -- -D warnings`: clean. `fmt-mine.sh`: exit 0 (after the narrow `rustfmt` it printed for two of my files). The full gate was not run.

`a_kind_alias_takes_its_types_lifecycle` passed before the change too: in a one-type ledger the collection's initial status is the type's.

## Files changed

`src/cli/boxes/{promote,write}.rs`, `src/librarian/lifecycle/{entry,schema,types,write}.rs`, `src/librarian/lifecycle/write/tests.rs`, `src/librarian/tools/create_lifecycle.rs`, `src/librarian/tracker_migration/{plan.rs,plan/tests.rs}`, `src/memory/intent/{boxes,decisions}.rs`.

## Self-review

- A readme with no `type`/`types`: `kind_statuses` is empty, `initial_for` falls back, `default_kind` gives the only kind as the CLI sites did before, `memory_setup` is unchanged.
- The `box decisions --json` / `box timeline --json` contract is not touched. No new `librarian` to `cli` dependency.
- No prompt surface states the old kind or initial-status rule (searched `src/prompts`, `.codescout/system-prompt.md`, the CLI card).
- Not covered by a test: `initial_for` at the three file-contract gates and `default_kind` in `target_planned`. They matter only with a `files` contract, which a typed readme cannot declare and no core type declares. `create_lifecycle`'s status is also unused for rendered content (the file carries the status from `render_entry`).

## Concerns

1. The brief's message and test disagree on order. The message example lists `open, taken, blocked, done, dropped, superseded`; the test requires `allowed` sorted. The message prints `allowed`, so it reads `blocked, done, dropped, open, superseded, taken`.
2. `doc(action="create", collection=..)` still requires `kind`. `create_lifecycle` has no site that picks one: it refuses in `preflight`, which reads no file, and an existing test pins that. Taking the default there means moving the check after the collection load, and for a one-kind legacy readme it would change behaviour. The box verbs and `memory` add do take the default.
3. The brief's `its statuses: ..` clause breaks the rule of `WriteProblem` texts (second clause starts with an imperative), pinned by `every_problem_text_names_its_remedy`. I kept the brief's words, excepted this one variant in that test and said so in the enum's doc comment. The alternative is `use one of its statuses: ..` with no exception.
4. Not changed, outside this task: the `close` and `edit --status` refusal hints of `memory/intent/boxes.rs` list the statuses of the whole collection, so in a mixed ledger they can name a status of another type. The write then refuses it with the kind's own list.
5. Minor, pre-existing shape: in a `type: bug` collection, an add of an undeclared kind with no `severity` is refused for the missing field before the undeclared kind (`required_for` falls back to all required fields).
