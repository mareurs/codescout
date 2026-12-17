# Task 6 report: built-in box templates become presets that name a type

Status: DONE_WITH_CONCERNS. Commit `eac71c6c9` on `box-v2-types` (parent `e527c75be`). Not pushed.

## What was built

- `templates/issues/readme.md`: `version: 4`, `type: bug`; kept `lifetime`, `singleton`, `summary`, `key_style`, `commit`, `rank`, `sink`, `hot_cap`, `stale_after`; removed `entry_kinds`, `statuses`, `initial_status`, `fields`, `hints`. Body unchanged (the diff touches frontmatter only).
- New `templates/adr/readme.md` (`type: decision`), `templates/laws/readme.md` (`type: law`, `key_style: name`), `templates/residuals/readme.md` (`type: task`). All three: `lifetime: ledger`, `singleton: false`, `version: 1`, `commit: new-entries`, `hot_cap: 12`. Bodies: adr 1281 B, laws 1607 B, residuals 828 B.
- `templates::builtin()`: `adr, constitution, issues, laws, residuals, runtime, scratch, worklog`; module doc updated.

## Where the brief could not be built as written

1. `docs/boxes/knowledge/adr/readme.md` has no "What goes in / How an entry lives" text: it holds an intro line and `## Entry template`. I took those two from it and wrote the two sections from the behaviour of the core decision type, using `.codescout/box/templates/adr` as a hint. Left out, because the preset does not ship them: the `proposal` kind, the `**Unanchored:**` marker (no code reads it), `check`/`heal` scripts, the anchor line limit.
2. The brief gives no `lifetime` and no `summary` for `laws`; both are required of a template. I used `ledger` and `rules and traps of a repository, each anchored at the files it is about`.
3. The brief gives no body for `residuals`; I wrote one.
4. The brief's source for `laws` has no `## Entry template`. Without one, `add --title` is refused (see item 7), so `laws` and `residuals` each got a three-line entry template.
5. `empty_repo` and `make` do not exist in the `new.rs` tests. An in-process `make` opens the real librarian context (`new.rs#through_the_door` calls `cli::open_ctx`), which would read the user's state. So the `new.rs` test of the brief's name goes through `door_input` + `collection_readme` (no I/O), and the real `box new` is tested in `tests/cli_box.rs`, whose fixture redirects all state.

## Tests

- Added in `templates.rs`: `the_built_in_presets_are_listed_in_name_order`, `every_preset_that_names_a_type_holds_no_type_key` (also pins which preset names which type, so it is not vacuous), `the_issues_preset_is_the_bug_type_with_a_ranking_of_names_the_type_declares`, `the_adr_laws_and_residuals_presets_are_committed_ledgers_with_a_short_body`.
- Added in `new.rs`: `box_new_issues_writes_a_readme_that_names_the_bug_type`.
- Added in `tests/cli_box.rs`: `every_typed_preset_makes_a_collection_that_files_with_a_title_and_takes_its_verbs`.
- Replaced: the temporary `librarian::lifecycle::types::tests::the_bug_type_agrees_with_the_issues_template` is deleted; the issues-preset-is-the-bug-type test above is its successor.
- Updated: the issues tests now read the expanded schema, not `Template::extra`; the version test (issues 4); the built-in name lists in `templates.rs`, `cli/boxes/mod.rs` and three refusal strings in `tests/cli_box.rs`; `new_issues_makes_a_ledger_...` looks for `type: bug` in place of `zombie: open`.

## TDD evidence

Red, tests written and no production change:

```
scripts/with-slot.sh cargo nextest run -p codescout --no-default-features --no-fail-fast -E "test(cli::boxes::templates) | test(cli::boxes::new) | test(librarian::lifecycle::types) | (binary(cli_box) & test(every_typed_preset))"
Summary: 106 tests run: 98 passed, 8 failed
```

Reasons: no `type: bug` in the written readme, `no built-in template named adr`, name list without the presets, issues at version 3. (`the_issues_statuses_are_five_open_and_four_terminal`, rewritten to read the schema, passed before and after: it is a guard, not a new behaviour.)

First green attempt (presets added): 6281 run, 9 failed. 8 were old literals; 1 was real: `["work/laws-items","add","--title",...]: NOT DONE — `body` is missing, and box `work/laws-items` has no `## Entry template``. Fixed by the entry templates.

## Final commands

```
scripts/with-slot.sh cargo nextest run -p codescout --no-default-features -E "test(cli::boxes) | test(librarian) | test(memory) | test(prompts) | binary(cli_box)"
  Summary [31.383s] 6281 tests run: 6281 passed, 7673 skipped
scripts/with-slot.sh cargo clippy --workspace --all-targets --no-default-features -- -D warnings
  Finished, no warnings (one `type_complexity` in the new test was fixed first)
./bundled/fmt-mine.sh
  refused tests/cli_box.rs (UNKNOWN owner; it was this task's edit); ran `rustfmt --edition 2021 tests/cli_box.rs`; rerun rc=0
```

`./scripts/gate.sh` was not run (Task 7 / integration).

## Item 4: readers of template frontmatter

Production readers of `Template::extra`: `templates.rs:96` (`parse`, validated through `collection_readme`, which expands types), `new.rs:389` (`door_input`, copies the keys into the new readme), `scratch.rs:355` (the scratch template, untyped). No production code reads `statuses`, `fields`, `entry_kinds`, `hints`, `rank` or `sink` from a template. `readme.rs#served` reads only the template body; `box new` (the list) prints name, lifetime, singleton, summary, origin; the root view prints names; the make answer prints paths and commit lines. So nothing a legacy template showed is lost. The card of a made collection (all four presets, run by hand) shows kinds, type with verbs, fields, statuses, initial status and `write:` from the expanded schema.

## Item 5: issues 3 to 4

Nothing compares a template's `version` with a box's `template_version`; the box value is only written by `box new` and shown by the card. Measured with the base binary (`scratchpad/codescout-base`) against this build:

- A collection made by the base binary (`template_version: 3`): `box <key> check`, card and `list` byte-identical, same exit codes; `box migrate` says `nothing to migrate` in both.
- A clone of this branch: every collection of `docs/boxes`, `check` and card: 82 calls, 0 differ. Root `box check` identical.
- Differences in that clone: the root view's `templates:` line and `box new`'s list gain `laws` and `residuals`.

## Item 7: end to end

Throwaway repository, new binary, state redirected:

| preset | `add` | notes |
|---|---|---|
| issues | `--title` + `--severity` | without severity: refused, names the values |
| adr | `--title` | kind `decision`, `accepted` |
| laws | `--title` | kind `law`, `new` |
| residuals | `--title` | kind `task` (the type's first kind), `open` |

Every command written in the three new bodies was also run: proposal add with `revisit_by`, `accept`, `adopt`, `drop`, `supersede`, `reaffirm`; the anchor refusal and `distinct_from`; `enforce`, `close ... superseded`; the 8192 B refusal, the `## ` split, the refused over-cap `edit`; `take`, `block`, `done`, `drop`. `check` gave no findings on all four.

## Concerns

1. **New `issues` collections refuse a second live bug on the same file.** The bug type has `anchored_kinds: [bug, friction]` and no `shared_anchor_kinds`; the old `issues` template had neither. Observed: `NOT DONE — a live entry holds the same anchor` for the second bug anchored at `src/a.rs` (the `distinct_from` retry is offered). This repository's `quality/bugs` sets `shared_anchor_kinds: ["bug"]`, which suggests the type should too. Not changed: it is the Task 1 type file, and a preset may not declare a type key beside `type`.
2. **New `issues` collections also take the kind `friction`** (type kinds `bug, friction`; default `bug`). Follows ruling R4.
3. **An existing box elsewhere starts to inherit the new `adr` text.** `claude-plugins` `docs/boxes/patterns/patterns` names `template: adr` and that repository has no `adr` template. Before: `check` noted `template adr not found`. After: the open view adds the preset's `## What goes in` and `## How an entry lives` (the box lacks those headings), and the note becomes `the body is 2779 of 3000 bytes`; exit codes unchanged (measured on a clone). The inherited proposal line (`--status proposed`) differs from that box's own `proposal` kind. The same holds for any box naming `adr`, `laws` or `residuals` with no repository template of that name. Boxes naming `residuals` found on this machine (claude-plugins, external consumer) have repository templates, which keep winning. A box can drop an inherited section with an empty section of the same heading. No existing readme was changed.
4. A template folder given to `box new` by path and named `adr`, `laws` or `residuals` (outside `.codescout/box/templates/`) is now refused as clashing with a built-in.
5. The `residuals` preset files kind `task` by default, not `residual` (ruling R6: the type's first kind).
6. A title-only `add` in the `laws` preset prints `bytes: 0 of 8192` although the entry holds the skeleton text. The add path was not changed here.
7. Task 7: `NEW_USAGE` and the guide do not yet name the presets or `type:`.

## Files changed

`src/cli/boxes/templates/{issues,adr,laws,residuals}/readme.md`, `src/cli/boxes/templates.rs`, `src/cli/boxes/new.rs` (test), `src/cli/boxes/mod.rs` (test list), `src/librarian/lifecycle/types.rs` (temporary test removed), `tests/cli_box.rs`.

The brief's commit pathspec named only the four readmes and `templates.rs`; the other four files hold tests that had to change with them.

## Follow-up: the bug type shares anchors (ruling on concern 1)

`types/bug.md` gets `shared_anchor_kinds: [bug, friction]`; `version` stays 1. This closes concern 1.

Tests, written first:
- `tests/cli_box.rs::bugs_and_frictions_share_an_anchor_where_decisions_and_laws_do_not`: in a collection made from `issues`, a second bug and then a friction anchored at the same file are filed with no `distinct_from` and name the holders as `related: ... [anchor]`; in collections made from `adr` and `laws`, a second entry at the file is refused.
- `types.rs::only_the_bug_kinds_share_an_anchor_alone_or_beside_decisions_and_laws`: `[bug]`, `[bug, decision]`, `[decision, bug]` and `[law, bug]` give `shared_anchor_kinds == [bug, friction]`; `decision`, `law` and `task` declare none.

Red before the change: the merged list was `[]`, and the second bug got `NOT DONE — a live entry holds the same anchor`. (A first red run failed earlier, on a missing git identity in the fixture; fixed in the test before this one.)

Refusal for decision and law: the tests that existed pin it for legacy readmes only (`memory::intent::boxes` `a_kind_not_in_shared_anchor_kinds_still_refuses_an_overlapping_anchor`, `memory::intent::decisions` `add_with_an_anchor_a_live_decision_holds_is_refused_and_distinct_from_lets_it_through`). None pinned it for the core types; the new end-to-end test does.

Results: nextest set 6283 run, 6283 passed; clippy `--no-default-features -D warnings` clean; `fmt-mine.sh` and `rustfmt --check` clean.

Notes:
- In a mixed ledger the kind of the NEW entry decides (`memory/intent/boxes.rs:411`, pinned by `the_kind_of_the_new_entry_decides_not_the_kind_of_the_held_one`): a new bug is filed at a file a live decision holds, while a new decision at a file a live bug holds is refused until `distinct_from`.
- The plan's Task 1 type table (and the spec table, if it lists anchor keys) does not name `shared_anchor_kinds` for `bug`; Task 7 may amend it.
- The `box check` and card comparison of item 5 was not rerun: no readme in this repository names a type.

## Fix round 1: what a box inherits from a template that names a type

Finding (Important): an untyped box naming `template: adr` was served the preset's verbs, which it refuses. This closes concern 3 of the first report.

Rule built (`cli/boxes/readme.rs`, `inherits` + `served`):
- a template that names no type: inherited as before;
- a template that names types: inherited only when the box's schema holds them. For a template with several types (`types: [..]`, possible for a repository template) the box must hold each one;
- the built-in `issues` (origin built-in, not just the name): inherited by every box that names it;
- when not inherited: the readme is served as written, no inherited bytes, no "template not found" note.

How the schema reaches `served`: its `template` argument is now `Option<(&str, &[String])>`, the template name and the box's types, from the new `CollectionSchema::template_with_types()`. `served` takes no schema and gains no dependency. `templates::types(t)` reads `type`/`types` of a template.

Readers of a template body: `served` has two production callers with a template, the open view (`open.rs`) and `check` (`check.rs`), and both pass the same pair, so the view, the budget line and the `check` finding agree. `new.rs` copies the intro and `## Entry template` into a new box, which holds the template's type. `scratch.rs` reads the untyped scratch body. `add` reads the entry template from the box's own readme.

Tests, written first:
- `tests/cli_box.rs::a_box_with_no_type_inherits_nothing_from_a_preset_that_names_one` (adr, laws, residuals): no taught verb, no `## How an entry lives`, no budget line; `check` answers exactly as for the same box without a `template:` line.
- `tests/cli_box.rs::a_box_made_from_a_preset_and_a_box_that_names_issues_still_inherit` (cases c and d; a guard, green before and after).
- `tests/cli_box.rs::a_repository_template_that_names_types_is_inherited_only_by_a_box_that_holds_them`: a repository `issues` naming `type: bug`, and a two-type template.
- `templates.rs::the_built_in_issues_body_teaches_no_natural_verb_of_the_bug_type`: no code span of the body calls `take`, `fix`, `mitigate` or `wontfix` (a one-word span names a status); the same reader finds `accept, adopt, drop` in the adr body.

Red before the change (4 run, 2 passed (the guards), 2 failed):
- (a): `adr: "adopt <entry>"` found in the open view, `readme: 3348 of 3000 bytes`.
- repository template: `work/untyped ... left: true right: false`.
- (a), `check` half alone (open assertions removed for one run, then restored): exit 1, `readme over budget (1): ... the body is 3348 bytes (783 from template adr)` against exit 0, `no findings.` for the box with no template line. So before the fix this could add a `check` finding, not only a note.

Commands after the change:

```
scripts/with-slot.sh cargo nextest run -p codescout --no-default-features --no-fail-fast -E "test(cli::boxes) | test(librarian) | test(memory) | test(prompts) | binary(cli_box)"
  Summary [31.853s] 6287 tests run: 6287 passed, 7673 skipped
scripts/with-slot.sh cargo clippy --workspace --all-targets --no-default-features -- -D warnings
  Finished, no warnings
./bundled/fmt-mine.sh
  rc=0
```

Against the base binary, rebuilt: this branch's clone, 82 `check` and card calls, 0 differ; a version-3 `issues` collection identical; `claude-plugins` `patterns/patterns` (clone): the open view is byte-identical to the base, `check` has the same exit code and differs only in that the note `template adr not found; the readme is read as written` is gone.

Concerns:
- A box that names a typed template and holds no such type now gets no note at all, also when its author expected the template's text. This is the ruling's wording.
- The rule looks at types, not verbs: a repository template with no type that writes natural verbs is still inherited as before.
