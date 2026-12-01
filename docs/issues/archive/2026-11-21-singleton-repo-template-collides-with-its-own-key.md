---
status: fixed
opened: 2026-11-21
closed: 2026-11-21
severity: medium
owner: marius
related: []
tags:
- cluster/unclassified
kind: bug
---

# BUG: a repository singleton template can never make its box: its own file holds the key

## Summary
`codescout box new <name>` for a template with `singleton: true` uses the template name as the
key of the box, and the `doc` door refused that key when the template is a repository file
(`.codescout/templates/<name>.md`): the door's key check read the stem of every checkout `.md`
file as a key and did not read the repository's key-space rule, so the template file already had
the key `<name>`. A built-in singleton is not affected (no file), and a non-singleton template is
not affected unless the key given equals the template name.

## Class fit
No class of the roster names it: the key namespace of the document store is repository-wide and
reads files that are not documents (templates), and the plan of `box new` did not account for it.

## Symptom (Effect)
`codescout box new notes --title N` with `.codescout/templates/notes.md` (`lifetime: ledger`,
`singleton: true`) answered `NOT DONE — the new collection docs/trackers/ledgers/notes/readme.md
has the key "notes", which .codescout/templates/notes.md already has (keys are repository-wide);
give the collection another folder name`. No file was made, and the refusal could not be met by
the caller: a singleton takes no other key.

## Reproduction
`tests/cli_box.rs`, `a_repository_singleton_template_makes_its_one_ledger`: a real git
repository, the template above, `codescout box new notes --title N`.

## Environment
Branch `feat/box-templates-20261121`, Task 4 of the plan `box-templates-and-new`.

## Root cause
Two readers of "which files have a key" disagreed. `check_key` in
`src/librarian/tools/create_lifecycle.rs` listed the checkout paths with git
(`git ls-files` of every `.md` file and every file under `docs/trackers`) and refused a key that any
path's stem had, without reading `.codescout/key-space.toml`. The key gate (`identity/gate.rs`
`check_tree`), the derived index scan (`derived/scan.rs`) and the other readers do read that file:
a subtree it lists has no key. A template file is not a document, but nothing listed
`.codescout/templates` there, so the librarian indexes template files as documents with keys unless
the repository excludes them. (A skip in the door alone, without the rule, would have let a
real clash through that the gate refuses at commit.)

## Evidence
The refusal text above, from the real binary on a real repository; the control in
`a_repository_singleton_template_makes_its_one_ledger`: with no key-space exclusion in the index,
`codescout key-gate` over the fixture reports the clash (exit 1), and with it, none (exit 0).

## Hypotheses tried
A skip of `.codescout/templates/` in `check_key` alone: refused after reading the code (the gate and
the derived index would still count the template file).

## Fix
Option (a'): `check_key` reads `.codescout/key-space.toml` once per call (`key_space::load`) and a
checkout path for which `KeySpace::is_outside` is true holds no key, as in the gate and the derived
scan. A path that is taken (`path exists`) is refused wherever it is. A key-space file that does not
parse is refused by name. A repository that has singleton templates lists `.codescout/templates`
under `exclude` in its `.codescout/key-space.toml` (this repository now does); `codescout box new`
adds a line to the refusal when the door's text names a file under `.codescout/templates/`:
`list .codescout/templates under exclude in .codescout/key-space.toml: a template file is not a
document, and commit that file together with the new box` (a second line, and a `"hint"` key under
`--json`). The commit that fixes it has the subject "fix(box): the door's key check honours
.codescout/key-space.toml, so a singleton template can make its box".

Consequence to know: a malformed `.codescout/key-space.toml` now refuses every `doc` create of an
entry or a collection, by name (before, the door ignored the file; the key gate exits 2 on it).

A make whose key-space file is untracked or differs from `HEAD` prints that file in its `commit it:`
block too (and `"also_commit"` under `--json`), because the key gate reads the key-space file from
the index, not from the working tree.

To do for Task 5: the usage text of `codescout box new` (and the template documentation) says that a
repository with its own singleton templates must list `.codescout/templates` under `exclude` in
`.codescout/key-space.toml`.

Done in Task 5: `NEW_USAGE` states the exclude rule (its last line), `codescout box help new` prints it,
and the `## Making a box` section of `.codescout/harness.md` states it too.

## Tests added
- `librarian::tools::create_lifecycle_tests`: `a_key_equal_to_a_stem_under_an_excluded_subtree_is_allowed`,
  `the_same_stem_outside_the_excluded_subtree_is_still_refused`,
  `without_a_key_space_file_a_template_stem_still_holds_its_key`,
  `a_malformed_key_space_file_is_refused_by_name`. Mutation: removing the `is_outside` filter fails
  the first two. On 2026-11-22 the fourth was replaced by
  `a_malformed_key_space_file_with_no_holder_does_not_stop_a_create` and
  `a_malformed_key_space_file_names_itself_when_a_holder_stops_the_create`: an unreadable
  key-space file now counts as an empty key space (operator ruling, residual
  `a-malformed-key-space-toml-in-the-working-tree-refuses-every`).
- `tests/cli_box.rs`: `a_repository_singleton_template_makes_its_one_ledger` (no longer ignored;
  also runs the key gate over the made repository), and
  `a_singleton_template_without_the_key_space_exclusion_is_refused_with_the_remedy`.

## Workarounds
Before the fix: make the ledger by hand with `doc(action="create", kind="collection", ...)`, with a
key other than the template name.

## Resume
N/A (fixed). Archive once the fix is verified on `experiments`.

## References
`docs/superpowers/` plan `2026-11-21-box-templates-and-new`, Tasks 4 and 5;
`.codescout/key-space.toml`; `src/librarian/identity/key_space.rs`.

## Fix provenance

- **SHA:** `efa0b9e0b` (`experiments`, on integration of `feat/box-templates-20261121`)
- **patch-id:** `bdc2563c83f4`
