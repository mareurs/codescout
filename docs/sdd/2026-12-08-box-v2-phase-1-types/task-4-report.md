# Task 4 report: natural verbs

Status: DONE_WITH_CONCERNS. Commit `ad9243e6f` on `box-v2-types`.

## Implemented

- `src/cli/boxes/natural.rs`: `pub(super) fn apply(args: BoxArgs, root: &Path) -> BoxArgs` and a
  helper `target`. Terminal target: `close <entry> <status> <rest>`; any other:
  `edit <entry> --status <status> <rest>`. Unchanged when: `root_form`, core verb, key is not one
  collection that loads, the types lack the verb, or there is no entry.
- `src/cli/boxes/mod.rs`: `mod natural;`, the call in `moved` (after `root_form`, before
  `as_root_verb`), module doc and `moved` doc.
- `tests/cli_box.rs`: six tests through the binary.

Choices inside the brief's rule:

- The key is read with `names::aim`, as the write path reads it, so a box of one collection has its
  verbs and a box of several does not.
- "Holds at least the entry" means: the first argument, `--json` aside, is neither a flag nor a JSON
  object. Inserting the status after a flag would make it the flag's value or the entry
  (`take --tag x <entry>` would read `taken` as the entry).

## Deviation from the brief: where the end-to-end tests live

The brief places them in `mod.rs` tests through `evaluate_run`/`run`. `evaluate_run` refuses writes,
`run` calls `process::exit`, and `write_run` opens the context from the process environment
(`LIBRARIAN_DB`, else the shared catalog), which a unit test must not do. They are in
`tests/cli_box.rs`, on the real binary with the fixture's isolated environment. `mod.rs` has one test
of the wiring in `moved` (it also covers "wins over a collection script of the same name").

## What `close <entry> fixed` checks today

It refuses: a status the box does not class terminal; an entry closed already; a move the readme's
`files:` contract binds while a file is missing; a status the entry's kind does not hold
(`StatusNotOfKind`); a result that is not a valid entry.

It does NOT check fix provenance. A bug with no `## Fix provenance` section and no `no_fix_commit`
closes as `fixed` (asserted in `fix_closes_a_bug_and_asks_nothing_close_does_not_ask`).
`doctor::closing_advisory` is computed in `doc(update)` and never refuses; no code in `src/cli` or
`src/memory` reads `fix_anchor_advisory`, so a box close does not print it. The refusal for a missing
anchor applies to a patch to `archived` (`update.rs`, `refuse_unanchored_archive`).

## TDD evidence

RED (stub `apply` returning `args`; the 18 new tests):

    Summary: 18 tests run: 8 passed, 10 failed
    take_moves_a_bug_to_taken:
      NOT DONE — box work/items has no verb "take"; its verbs: none

The 8 that passed at RED are the "left alone" cases, the type-table guard, and the two deferred
Task 3 findings (kind alias in `[task, law]` gives `new`; `close`/`edit --status` of another type's
status is refused and the file is unchanged). Task 3 already behaves so; these are regression tests.

GREEN:

    18 tests run: 18 passed
    -E "test(cli::boxes) | test(librarian) | test(memory) | binary(cli_box)": 6061 passed
    clippy --workspace --all-targets --no-default-features -D warnings: clean

`fmt-mine.sh` refused `natural.rs` and `cli_box.rs` (unknown ownership); I ran the narrow `rustfmt`
command it printed. The full gate was not run, as instructed.

## Required outcomes

- `block <entry>` alone: refused, `status "blocked" needs a revisit_by date`, file unchanged.
  `block <entry> '{"fields":{"revisit_by":"2099-01-01"}}'` succeeds. `edit` takes `--status` with
  that JSON. `enforce` goes the same `edit` way; it has no end-to-end test of its own.
- Verb of another type in `[bug, task]` (`fix` on a task, `done` and `block` on a bug): refused with
  `status "…" is not a status of kind "…"`, file unchanged.

The second holds because no core type holds the target status of a verb it lacks. The refusal comes
from the status, not from the verb. `a_type_that_holds_the_target_of_a_verb_has_that_verb` guards
this; a new type that breaks it needs a per-kind verb check.

## Self-review

- Legacy readme: `schema.verbs` is empty, so nothing is rewritten.
- Core verb names: already guarded by
  `types.rs::a_natural_verb_targets_a_status_of_its_type_and_never_a_core_verb_name`.
- Read contract: unchanged.

## Concerns

1. `box <ledger> done --help` (no entry) answers `no verb "done" in box …`, and a refused form such
   as `take --tag x <entry>` answers `has no verb "take"; its verbs: none`. Both are true of scripts
   and misleading for a typed ledger. Expected to be addressed where natural verbs are listed
   (Task 5); the flag-before-entry form is worth checking there.
2. The rewrite prints no line saying what it read (`fix` as `close … fixed`), which the build-for-the-agent
   law 6 would suggest; the brief's `-> BoxArgs` signature has no channel for a note.
3. The usage row records `close`/`edit`, so natural verb use cannot be counted from `usage.db`.
4. A box of several collections does not take natural verbs, even when the entry names one
   collection (`on_box::route` is not asked).
5. `load_collection` is strict, as the brief names it: one unreadable entry file makes a natural verb
   answer "no verb". `load_collection_lenient` would read the same schema.
6. The `block` refusal names `revisit_by` but not how to pass it (existing message of `edit`).
7. No prompt surface or user doc was changed here.
